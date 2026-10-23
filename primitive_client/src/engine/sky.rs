//! Sky, sun and fog colour, derived from the server's world clock.
//!
//! The time of day is *server state*, not a local animation: the server
//! sends `TimeSync` and the client interpolates between those messages at
//! the day length it was told in `Welcome`. Two players standing next to
//! each other therefore see the same sunset at the same moment, which is
//! the whole point of syncing it rather than each client running its own
//! clock.
//!
//! Only the sun *direction* and *strength* change here. The per-block
//! light levels baked into the chunk meshes never move, so a full
//! day/night cycle costs zero re-meshing -- the shader does
//! `max(skylight × daylight, blocklight)` per fragment.

use glam::Vec3;

/// How much light there is with the sun below the horizon.
///
/// **This used to be 0.09 and read "so a moonlit night is navigable
/// rather than pitch black".** That was a defensible decision and it is
/// not the one this game makes any more: at 0.09 a midnight meadow came
/// out at a mean of 28 out of 255 -- dim daylight, not night. Every
/// shape in the world was still legible, so nothing about the dark was
/// a reason to do anything: no reason to carry fire, no reason to stop
/// walking, no reason for a camp to be anywhere in particular.
///
/// A quarter of that is what makes night a *thing that happens to you*
/// rather than a colour grade. What survives at 0.03 is the silhouette
/// against the sky and the ground immediately underfoot; what does not
/// is the far side of a field. That is the shape of a real night, and
/// it is the shape that makes a campfire worth the wood.
///
/// **Navigable is still true, and it is now true for a reason instead
/// of by subsidy.** Fire is early, cheap and already in the game; a
/// player who wants to travel at night lights the way, and one who does
/// not waits. Anybody who would rather not play that game raises
/// `ambient_light`, which is a setting and exists precisely for this
/// -- see `ClientSettings::ambient_light`, which was lowered with it.
///
/// **And this number is no longer the whole of how dark midnight is.**
/// Measured on an open meadow at midnight with the player's own
/// settings (`how_dark_the_night_is`): the ground came out at 13.5
/// levels of 255, of which the moonlight below was worth 4.8 and
/// `ambient_light` was worth 7.1. The floor was outshining the moon
/// nearly two to one, and lowering this constant could therefore only
/// ever reach a third of what a player could see -- which is why
/// "darker" had to be asked for twice. The shader takes the *larger* of
/// the two now rather than adding them (see `shade`), so at midnight
/// the world sits on the ambient floor and this number decides the
/// twilight that leads down to it.
const NIGHT_INTENSITY: f32 = 0.03;

/// What the moon makes of the night, as multiples: of [`NIGHT_INTENSITY`]
/// (`MOONLESS` and `FULL_MOON`) and of the ambient floor under open sky
/// (`MOONLESS_FLOOR` and `FULL_MOON_FLOOR`), with no moon up and with a full
/// moon high. See `primitive_shared::moon` for the phases.
///
/// **The floor is the half that shows.** At midnight the world sits on the
/// ambient floor (see the note on `NIGHT_INTENSITY`), so a moon that only
/// scaled the twilight figure would change nothing a player could see after
/// dusk. Under a roof or in a cave the floor is untouched -- the scale is
/// taken in proportion to the sky a face can see (`shade_lit_sky`) -- so a
/// moonless night is dark in the open and a cave is exactly as dark as it was.
///
/// The numbers make the full moon a night to walk through and the new moon
/// one to stay by the fire: the old single night sits between them, a little
/// nearer the dark end, because the old night is what "the dark is a thing
/// that happens to you" was written for.
const MOONLESS: f32 = 0.35;
const FULL_MOON: f32 = 1.8;
const MOONLESS_FLOOR: f32 = 0.45;
const FULL_MOON_FLOOR: f32 = 1.35;

/// How bright it is at the moment the sun touches the horizon.
///
/// **The two halves of the day curve meet here, and until now they did
/// not.** The figure below the horizon was written to fade from this
/// down to the night floor, and the figure above it was written to
/// climb from the *night floor* up to noon -- so at the instant the sun
/// reached zero the light dropped to 0.09, and the next instant it was
/// back at 0.35. A dive into darkness and a jump out of it, both inside
/// a fifth of a second at the day length this game runs.
///
/// Measured over the whole day at a thousandth of it per sample, the
/// largest single step was **0.2472** and it sat at 0.751 -- sunset,
/// exactly. Joined, the largest step anywhere is **0.0310**, and it is
/// at dawn where the sun is climbing fastest. Noon and midnight are
/// unchanged, and so is every value after the sun is down: the night
/// branch was right, and it is the day branch that now ends where the
/// night branch begins.
///
/// That the sun on the horizon leaves a third of the light is not a
/// concession to the arithmetic. It is civil twilight, and a world that
/// went night-dark the moment the disc touched the hills would be
/// wrong in the other direction.
const DUSK_INTENSITY: f32 = 0.35;

/// How steeply the light falls once the sun is under the horizon: the power
/// the sun's depth is raised to between [`DUSK_INTENSITY`] and the night.
///
/// **"Ночь быстро наступает".** It was eight, which is close to the real
/// thing -- on Earth the light is all but gone by the time the sun is
/// eighteen degrees down, and eight puts this curve there too. The trouble is
/// that a day here is not a day: twenty minutes against twenty-four hours,
/// seventy-two times faster, and a physically right twilight inside it lasts
/// **forty-five seconds**. A player who turns round at sunset finds it night.
///
/// Three ways to give dusk back were weighed:
///
/// * *Lengthen the day alone.* Real dusk is a thirtieth of a day, so a day
///   long enough for a two-minute dusk is an hour long, and the night in it
///   half an hour.
/// * *Hold the light and then drop it.* A plateau followed by a fall is the
///   hole this curve was written to close -- see [`DUSK_INTENSITY`].
/// * **A gentler power (chosen).** The shape stays a fall from dusk to the
///   night floor, with midnight and noon untouched; only its middle is
///   stretched. At four, dusk takes a hundred seconds of a twenty-minute day
///   -- the sky has time to go through its colours and a player has time to
///   get home. It is the day that is compressed, so the twilight inside it is
///   stretched to match; `dusk_takes_minutes_rather_than_three_quarters_of_one`
///   is what holds it there.
const TWILIGHT_FALL: i32 = 4;

/// The clear sky with the sun well up, at every lighting step. The fog
/// under water measures the hour against it (`fog::Fog::color`).
pub(crate) const DAY_SKY: Vec3 = Vec3::new(0.53, 0.80, 0.92);
const SUNSET_SKY: Vec3 = Vec3::new(0.85, 0.45, 0.28);
const NIGHT_SKY: Vec3 = Vec3::new(0.02, 0.03, 0.08);

/// What the moon makes of the night sky's colour, as multiples of
/// [`NIGHT_SKY`]: with no moon up, and with a full moon high.
///
/// **The sky was the one part of the night the moon did not reach.** The
/// first pictures of the phases (`what_the_moon_looks_like`) had the ground
/// under the new moon plainly darker than under the full, and a frame only
/// thirteen per cent darker, because the half of it that was sky was the same
/// blue on both nights. A moonless sky is the darker one, and the fog is
/// drawn from this colour, so the horizon goes with it.
const MOONLESS_SKY: f32 = 0.6;
const FULL_MOON_SKY: f32 = 1.3;

/// How fast the sky catches up with the weather, in units of `overcast`
/// per second.
///
/// A twelfth, so a clear sky takes about twelve seconds to become a full
/// storm and as long again to clear. Long enough to be a front arriving
/// rather than a switch being thrown, short enough that a player who
/// typed `/weather storm` sees it happen rather than wondering whether
/// the command worked.
const OVERCAST_RATE: f32 = 1.0 / 12.0;

/// How much light a bolt of lightning adds at the top of its flash.
///
/// **More than a clear noon** (`sun_intensity` runs to one), because a
/// bolt is brighter than the sun for the fifth of a second it lasts and
/// because the flash has to read *through* the storm that darkened
/// everything to half. Under that half-light this puts the world at
/// something over full daylight and takes it away again -- which is the
/// afterimage, and the reason a strike is noticed from indoors.
const FLASH_LIGHT: f32 = 0.9;

/// ...and how far a flash pulls the sky itself toward white. Less than
/// the ground takes: the cloud deck lights up, it does not turn into
/// daylight.
const FLASH_SKY: f32 = 0.55;

pub struct Sky {
    /// The hour the sky is drawn at, as the world's age in days with the
    /// hour in the fraction -- the calendar and the clock in one number, so
    /// the season and the hour cannot disagree about which day it is. `f64`
    /// for the server clock's reason (`WorldClock::origin`).
    shown: f64,
    /// 0.0 = midnight, 0.5 = noon: `shown` wrapped, kept beside it for the
    /// many readers that want only the hour. Written by the sky whenever the
    /// clock moves; a write from outside is overwritten on the next frame.
    pub time_of_day: f32,
    day_length_seconds: f32,
    /// What the server last said the clock read, and how long ago by this
    /// side's frames; `None` for a sky no server has spoken to, which runs on
    /// its own. See `run_the_clock`.
    told: Option<Told>,
    /// A sync read off the socket this frame and not yet taken: see
    /// `on_server_sync`.
    news: Option<News>,
    /// What is falling out of it. See `set_weather`.
    weather: primitive_shared::weather::Weather,
    /// How far the sky has *actually* got toward that weather, 0..1.
    ///
    /// Weather arrives over a socket as a step -- one message, and it
    /// was clear and now it is a storm. A sky that took the step
    /// literally would go from blue to slate between two frames, which
    /// no weather has ever done and which reads as the renderer
    /// glitching rather than as a front coming in. So the *message* is
    /// instant and the *sky* is not: this eases toward
    /// `weather.intensity()` at `OVERCAST_RATE`, and everything the
    /// weather touches -- the light, the sky colour, the cloud deck --
    /// reads this rather than the enum.
    overcast: f32,
    /// Seconds of flash left off a bolt of lightning, counting down from
    /// `lightning::FLASH_SECONDS`.
    ///
    /// **The bolt is drawn as light rather than as a shape**, which is
    /// the whole of it: a mesh of a forked line needs a pass, a shape
    /// that reads from every angle and a place in the draw order, and
    /// what a player actually registers is that the world went white for
    /// an instant -- including the walls of the cave they were standing
    /// in the mouth of, which a bolt drawn in the sky would not light at
    /// all. See `flash`.
    flash: f32,
    /// Seconds since this sky was made.
    ///
    /// The cloud layer is the only thing that reads it, and it has to:
    /// `time_of_day` wraps at midnight, and a drift driven by a number
    /// that wraps snaps the whole sky back to where it was a day ago.
    /// Clouds are also the one part of the sky nobody expects two
    /// players to agree about, so a purely local clock costs nothing.
    elapsed: f32,
    /// How far the wind has carried the cloud deck, in the units the sky
    /// shader samples the layer in (`CLOUD_SCALE` a block), wrapped at
    /// `CLOUD_WRAP`. See `blow_the_clouds`.
    cloud_drift: glam::Vec2,
}

/// How many of the cloud layer's sampling units one block is -- the
/// `0.0022` in `sky.wgsl` where the view ray meets the deck. The two have to
/// agree or the deck moves at a speed that is not the wind's.
const CLOUD_SCALE: f32 = 0.0022;

/// Where the drift wraps, in those units, so a session left running for a
/// week does not sample the picture at a coordinate a float cannot hold.
///
/// **Thirteen tiles, and not one.** The wrap has to land the deck exactly on
/// itself: a whole number of tiles of the picture (`CLOUD_TILE`, six, in
/// `sky.wgsl`) *and* a whole number of the grid's cells (`CLOUD_PIXEL`,
/// 0.026) -- one tile is 230.8 cells, so wrapping at six jumped every cloud a
/// fraction of a cell sideways every few minutes of storm. Seventy-eight is
/// three thousand cells.
const CLOUD_WRAP: f32 = 78.0;

/// How fast the deck runs, in blocks a second: a floor that even a dead
/// calm keeps (a sky whose clouds stood still would read as a painting), and
/// the wind's own strength on top.
///
/// **The weather's clouds run with the weather's wind** (`raft::wind`), and
/// it was a fixed slant on a local clock -- the same slow drift toward the
/// same corner whatever the sail below it was braced against. A storm deck
/// crossing the sky at four times the pace of a fair one is most of what a
/// squall looks like before any rain has fallen, and the direction is the
/// one the rain slants in and the raft is pushed, so the three agree.
/// Twelve at full strength is a real gale's cloud at the height the deck is
/// drawn (a block is a metre): fast enough to see move in a glance, not so
/// fast the pixels of the grid flicker across a cell a frame.
const CLOUD_CALM_SPEED: f32 = 1.2;
const CLOUD_WIND_SPEED: f32 = 12.0;

/// The server's word on the clock, as the sky holds it.
struct Told {
    /// What the clock read, in days.
    days: f64,
    /// Seconds of this side's frames since it was taken.
    since: f32,
    /// How many times the server's clock had been set, when it said so;
    /// `None` until a sync off the wire has said (`Welcome` does not).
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

/// How fast the sky closes a gap behind the server's clock, as a share of
/// the gap a second: the gap halves in about a third of a second. See
/// `run_the_clock`.
const CATCH_UP: f32 = 2.0;

impl Sky {
    pub fn new(time_of_day: f32, day_length_seconds: f32) -> Self {
        let hour = time_of_day.rem_euclid(1.0);
        Self {
            shown: f64::from(hour),
            time_of_day: hour,
            day_length_seconds: day_length_seconds.max(1.0),
            told: None,
            news: None,
            // A world opens dry, and so does a session: the server
            // sends the real weather with the handshake, and starting
            // from clear means the first frame is never a storm that
            // clears a moment later.
            weather: primitive_shared::weather::Weather::Clear,
            overcast: 0.0,
            flash: 0.0,
            elapsed: 0.0,
            cloud_drift: glam::Vec2::ZERO,
        }
    }

    /// Seconds since this sky was made -- the cloud drift's clock.
    pub fn elapsed(&self) -> f32 {
        self.elapsed
    }

    /// What the clock reads, taken at once: the session's first word
    /// (`Welcome`), and every tool or test that wants a sky at an hour. A
    /// sync off the wire goes through [`on_server_sync`](Self::on_server_sync).
    pub fn on_time_sync(&mut self, time_of_day: f32, world_days: f32) {
        self.take(Told::read(time_of_day, world_days), None, false);
    }

    /// The clock as `Welcome` has it, taken at once, with how many times it
    /// had been set (`Welcome::clock_jumps`) -- so the first `/time` after
    /// joining is known for one.
    pub fn on_welcome(&mut self, time_of_day: f32, world_days: f32, clock_jumps: u32) {
        self.take(Told::read(time_of_day, world_days), Some(clock_jumps), false);
    }

    /// A `TimeSync` off the wire, with the count of times the server's clock
    /// has been set (`ServerMessage::TimeSync::jumps`).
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
    /// far apart to be drift**; otherwise the sky stays where it is and
    /// `run_the_clock` closes the gap. A *large* gap is not drift -- it is a
    /// session that has just begun, or a client that was asleep -- and easing
    /// onto that is the sun visibly sliding across the sky, which a player
    /// reported once. And a `/time`, however small, is somebody putting the
    /// sun somewhere: it used to be told from drift by size alone, so a
    /// `/time` of a few minutes slid there over a second or two. The server
    /// says when its clock was set now (`jumps`), and that is taken at once.
    fn take(&mut self, days: f64, jumps: Option<u32>, set: bool) {
        if self.told.is_none() {
            // The first word: until now this sky knew the hour and not the
            // day (`Sky::new`). The hour is kept and the day is the
            // server's, the one nearest -- so an hour a little before
            // midnight against a server just past it is a little behind,
            // not most of a day.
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

    /// The world's age in days with the hour in the fraction: the hour the
    /// sky is drawn at and the calendar it is in, which are one number here
    /// as they are on the server (`primitive_shared::season`, "how time is
    /// told").
    pub fn world_days(&self) -> f32 {
        self.shown as f32
    }

    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.elapsed += dt;
        self.run_the_clock(dt);
        if let Some(news) = self.news.take() {
            self.take(news.days, news.jumps, news.set);
        }
        self.flash = (self.flash - dt).max(0.0);
        self.step_the_weather(dt);
        self.blow_the_clouds(dt);
    }

    /// The hour moved on by `dt` seconds of this side's frames.
    ///
    /// A sky no server has spoken to (the menu's backdrop, a tool's picture)
    /// runs on its own at the day's pace. One a server has spoken to runs
    /// toward what the server last said plus the time since, **never further
    /// past it than one sync** (`TIME_SYNC_SECONDS`), and never backwards:
    ///
    /// * *behind* -- a hitch, a long frame, a sync that came late -- it runs
    ///   a little faster than the day until it is there ([`CATCH_UP`]): fast
    ///   enough that nobody waits on it, slow enough that a sun a few seconds
    ///   behind is not seen to leap;
    /// * *ahead* -- a server held still, stalled, or slower than its own tick
    ///   rate -- it stands until the server's word passes it.
    ///
    /// **It used to run freely and be pulled back.** The sky stepped itself
    /// by the client's frames and eased onto each sync from wherever that had
    /// got it, so the day ran on the client: a server held for twenty seconds
    /// had a client twenty seconds of sun ahead of it, and a server at half
    /// its pace had a client whose sun went forward and was drawn back every
    /// two seconds (`clock_tests` measured both). Rejected: drawing the sky a
    /// sync behind and interpolating between the last two, as remote players
    /// are drawn. It is never ahead by construction, but it is always two
    /// seconds late -- a `/time` included, unless special-cased -- and a late
    /// sync stops it all the same, which this does no worse.
    fn run_the_clock(&mut self, dt: f32) {
        let day = f64::from(self.day_length_seconds);
        let pace = f64::from(dt) / day;
        if let Some(told) = self.told.as_mut() {
            told.since += dt;
            let reach = told.days + f64::from(told.since.min(primitive_shared::protocol::TIME_SYNC_SECONDS)) / day;
            let mut next = self.shown + pace;
            if next < reach {
                next += (reach - next) * f64::from((dt * CATCH_UP).min(1.0));
            }
            self.shown = next.min(reach).max(self.shown);
        } else {
            self.shown += pace;
        }
        self.time_of_day = self.shown.rem_euclid(1.0) as f32;
    }

    /// A bolt came down. See `flash`.
    ///
    /// **Wherever it came down.** The flash is not aimed: a bolt behind
    /// a player lights the wall in front of them, which is the thing
    /// that makes one at the edge of sight worth having. Where it fell
    /// is carried by the sound instead (`Soundscape::lightning`), which
    /// is where a player's sense of direction and distance actually
    /// comes from.
    pub fn strike(&mut self) {
        self.flash = primitive_shared::lightning::FLASH_SECONDS;
    }

    /// How much of the flash is left, 0..1, eased so it goes out rather
    /// than switching off.
    ///
    /// Squared on the way down: the light of a bolt is gone almost at
    /// once and leaves the afterimage, and a linear fade over two
    /// hundred milliseconds reads as a lamp being turned up.
    pub fn flash(&self) -> f32 {
        let t = (self.flash / primitive_shared::lightning::FLASH_SECONDS).clamp(0.0, 1.0);
        t * t
    }

    /// Moves the deck on with the world's wind.
    ///
    /// Integrated rather than worked out from the clock, because the wind
    /// veers: a position that was `wind * time` would swing the whole sky
    /// round the player every time the direction changed, where a deck that
    /// has been *carried* just starts going the new way from where it is.
    ///
    /// The sign is the shader's: the layer is sampled at `world + drift`, so
    /// for the clouds to travel *toward* the wind the drift runs against it.
    fn blow_the_clouds(&mut self, dt: f32) {
        let wind = primitive_shared::raft::wind(self.world_days(), self.weather);
        let (sin, cos) = wind.toward.sin_cos();
        let speed = CLOUD_CALM_SPEED + CLOUD_WIND_SPEED * wind.strength;
        let step = glam::Vec2::new(cos, sin) * speed * CLOUD_SCALE * dt.max(0.0);
        self.cloud_drift = (self.cloud_drift - step).rem_euclid(glam::Vec2::splat(CLOUD_WRAP));
    }

    /// How far the wind has carried the deck, for the sky shader. See
    /// `blow_the_clouds`.
    pub fn cloud_drift(&self) -> glam::Vec2 {
        self.cloud_drift
    }

    /// How much of the weather's rain has reached the ground yet, 0..1.
    ///
    /// **The cloud comes first and the rain after it.** The message is a
    /// step and the deck eases in over a quarter of a minute (`overcast`),
    /// but the drops used to start on the frame the message came -- a
    /// downpour out of a sky that was still blue, the clouds catching up
    /// with the rain rather than bringing it. Now nothing falls until the
    /// deck is half way to the weather's own cover, and the shower is at
    /// full strength only once the sky has closed: a player sees the light
    /// go and the clouds run dark and has a few seconds to act on it, which
    /// is what the sky over a real front gives.
    ///
    /// Rejected: a forecast from the server, so the deck could darken a
    /// minute ahead. It would be a message and a saved field for a warning,
    /// and the rain in this game is a five-minute spell -- the few seconds
    /// the eased deck gives are the warning at the scale the weather has.
    /// When the weather clears the rain stops at once and the deck lingers,
    /// which is the right way round as well.
    pub fn rain_arrived(&self) -> f32 {
        let wanted = self.weather.intensity();
        if wanted <= 0.0 {
            return 0.0;
        }
        let t = ((self.overcast / wanted - 0.5) / 0.4).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    fn step_the_weather(&mut self, dt: f32) {
        // The front rolls in. A step toward the weather rather than at
        // it, so the whole sky -- light, colour and cloud deck -- moves
        // together and takes about a quarter of a minute to do it.
        let wanted = self.weather.intensity();
        let step = OVERCAST_RATE * dt.max(0.0);
        self.overcast = if self.overcast < wanted {
            (self.overcast + step).min(wanted)
        } else {
            (self.overcast - step).max(wanted)
        };
    }

    /// How thoroughly the sky is covered, 0..1 -- the eased figure, not
    /// the enum's. What the cloud deck is drawn from and what the light
    /// is dimmed by.
    pub fn overcast(&self) -> f32 {
        self.overcast
    }

    /// Height of the sun above the horizon, -1..1. 0 = exactly at the
    /// horizon, 1 = directly overhead.
    pub fn sun_elevation(&self) -> f32 {
        ((self.time_of_day - 0.25) * std::f32::consts::TAU).sin()
    }

    /// Direction the sunlight *travels* (from the sun toward the ground),
    /// which is what the shader wants for a dot product against a face
    /// normal.
    pub fn sun_direction(&self) -> Vec3 {
        let angle = (self.time_of_day - 0.25) * std::f32::consts::TAU;
        // A little Z tilt so faces on the north/south axis aren't lit
        // perfectly evenly all day, which reads as flat.
        let to_sun = Vec3::new(angle.cos(), angle.sin(), 0.25).normalize();
        -to_sun
    }

    /// Direction the moonlight travels, as [`sun_direction`](Self::sun_direction)
    /// is for the sun.
    ///
    /// **Placed by the phase.** The moon rides the sun's circle, behind the
    /// sun by the share of a turn its phase is (`moon::phase`): beside the sun
    /// at the new moon, and so up by day and not at night; opposite it at the
    /// full moon, up all night; high in the evening at first quarter and in
    /// the morning at the last. The sky draws the lit part from where the sun
    /// is (`sky.wgsl`), so this is also what gives a crescent its shape.
    pub fn moon_direction(&self) -> Vec3 {
        let angle = (self.time_of_day - 0.25) * std::f32::consts::TAU
            - primitive_shared::moon::phase(self.world_days()) * std::f32::consts::TAU;
        -Vec3::new(angle.cos(), angle.sin(), 0.25).normalize()
    }

    /// How much moonlight falls on open ground, 0..1: how much of the moon is
    /// lit, times how high it stands. A full moon still under the horizon
    /// lights nothing, which is what makes the evening before a full moon
    /// dark until it rises.
    pub fn moonlight(&self) -> f32 {
        let height = -self.moon_direction().y;
        primitive_shared::moon::illumination(self.world_days()) * smoothstep(0.0, 0.25, height)
    }

    /// What the ambient floor under open sky is scaled by: one by day, and at
    /// night from `MOONLESS_FLOOR` to `FULL_MOON_FLOOR` by the moonlight.
    /// Eased in over the last of the dusk so the floor does not step when the
    /// sun goes down.
    pub fn night_floor(&self) -> f32 {
        let moon = MOONLESS_FLOOR + (FULL_MOON_FLOOR - MOONLESS_FLOOR) * self.moonlight();
        let day = smoothstep(-0.2, 0.0, self.sun_elevation());
        moon + (1.0 - moon) * day
    }

    /// The moon as the shaders read it (`Globals::moon`): the direction its
    /// light travels, and the night floor's scale less one -- so a tool that
    /// fills its globals with zeroes draws the night as it always was.
    pub fn moon_uniform(&self) -> [f32; 4] {
        let direction = self.moon_direction();
        [direction.x, direction.y, direction.z, self.night_floor() - 1.0]
    }

    /// The direction the moon's face is lit from, as the sky shader lights
    /// it (`moon_face::face`): leaning from the moon toward the sun, by
    /// exactly the angle the month puts between them.
    ///
    /// **Not the sun's own direction, though that is where the light comes
    /// from.** The moon rides the sun's circle, and that circle is tilted a
    /// quarter toward the south, so the angle between the two in the sky
    /// is not the month's angle: at the full moon it is 152 degrees, not
    /// 180, and lit from the real sun a full moon kept a dark sliver down
    /// one edge -- six per cent of its face, on the one night it has to be
    /// whole. Lit from here, the share of the face that is lit is
    /// `moon::illumination` to the pixel, and the lit side still faces the
    /// sun.
    pub fn moon_light(&self) -> Vec3 {
        let to_moon = -self.moon_direction();
        let to_sun = -self.sun_direction();
        let elongation = primitive_shared::moon::phase(self.world_days()) * std::f32::consts::TAU;
        let toward_sun = (to_sun - to_moon * to_sun.dot(to_moon)).normalize_or(to_moon.any_orthonormal_vector());
        // The sine's size and not its sign: waning or waxing, the lit side
        // is the sun's side.
        to_moon * elongation.cos() + toward_sun * elongation.sin().abs()
    }

    /// The night sky as the sky shader reads it (`Globals::stars`): the
    /// three rows of `stars::sky_frame` -- the first carrying tonight's
    /// moonlight in w, which puts the faint stars and the band out -- and
    /// `moon_light` with how much of the moon is lit.
    ///
    /// `latitude_degrees` is the player's (`WorldGen::latitude_degrees`);
    /// none, as in the test world, is the equator, where the pole is on the
    /// horizon -- the sky this game had before it had latitudes.
    pub fn star_uniform(&self, latitude_degrees: Option<f32>) -> [[f32; 4]; 4] {
        let frame = crate::engine::stars::sky_frame(self.time_of_day, self.world_days(), latitude_degrees.unwrap_or(0.0));
        let (x, y, z) = (frame.row(0), frame.row(1), frame.row(2));
        let light = self.moon_light();
        [
            [x.x, x.y, x.z, self.moonlight()],
            [y.x, y.y, y.z, 0.0],
            [z.x, z.y, z.z, 0.0],
            [light.x, light.y, light.z, primitive_shared::moon::illumination(self.world_days())],
        ]
    }

    /// How strongly skylight is scaled right now.
    /// What the sky is doing, as the server last said.
    ///
    /// A field here rather than a parameter on everything downstream,
    /// because *everything* downstream wants it: the sun that lights the
    /// blocks, the colour behind the terrain, and the fog that is drawn
    /// from that colour. One multiply in `sun_intensity` and one blend
    /// in `sky_color` makes a storm dark all the way through, and the
    /// alternative is the same two changes made in four files that each
    /// hold a quarter of the answer -- which is the arrangement `fog`
    /// was written to end.
    pub fn set_weather(&mut self, weather: primitive_shared::weather::Weather) {
        self.weather = weather;
    }

    /// What it is doing, for anything that wants to ask rather than be
    /// told. Nothing does today; the field is written by the frame loop
    /// and read by the two functions below it.
    #[allow(dead_code)]
    pub fn weather(&self) -> primitive_shared::weather::Weather {
        self.weather
    }

    /// How strongly the world is lit right now, weather included.
    ///
    /// **The weather multiply was missing.** The note on `set_weather`
    /// has always said a storm is dark all the way through -- one
    /// multiply here, one blend in `sky_color` -- and only the second
    /// half of it was ever written. So a storm greyed the sky and left
    /// the ground lit like noon, which is the one arrangement that
    /// reads as a bug rather than as weather: the light says midday and
    /// the sky says otherwise. It is here now, on the eased figure, so
    /// the world darkens as the front arrives rather than at the moment
    /// the packet lands.
    /// **...and the bolt, which is the one thing that makes it brighter.**
    /// A storm at noon leaves about half the light (`daylight_under`);
    /// for a fifth of a second a bolt puts the whole of it back and a
    /// good deal more, which is why a strike at night is the only time a
    /// player sees the far side of the valley.
    pub fn sun_intensity(&self) -> f32 {
        self.clear_sun_intensity() * self.daylight_factor() + FLASH_LIGHT * self.flash()
    }

    /// What the weather leaves of the daylight, from the eased overcast
    /// rather than from the enum.
    ///
    /// `Weather::daylight_factor` is the same curve at the two ends and
    /// cannot be used directly, because it takes the enum -- which
    /// steps. Both go through `weather::daylight_under`, so the sky and
    /// the light cannot come to disagree about how dark a storm is.
    fn daylight_factor(&self) -> f32 {
        primitive_shared::weather::daylight_under(self.overcast)
    }

    /// The sun with the weather taken off again: what it would be doing
    /// over a clear sky.
    ///
    /// The sky colour needs this one rather than the public figure, or
    /// the storm grey would be dimmed by the storm twice over and a
    /// rainy noon would come out darker than the night it is blended
    /// against.
    fn clear_sun_intensity(&self) -> f32 {
        let e = self.sun_elevation();
        if e <= 0.0 {
            // Below the horizon: fade from dusk to the night floor over
            // the last of the light rather than cutting to black. The night
            // is the moon's: see `MOONLESS` and `FULL_MOON`.
            let night = NIGHT_INTENSITY * (MOONLESS + (FULL_MOON - MOONLESS) * self.moonlight());
            night + (1.0 + e).max(0.0).powi(TWILIGHT_FALL) * (DUSK_INTENSITY - night)
        } else {
            // ...and above it, climb from that same dusk figure to
            // noon. Reading the two from one constant is the whole fix:
            // written separately they disagreed, and the disagreement
            // was a hole in the light at the exact moment a player
            // watches the sky. See `DUSK_INTENSITY`.
            (DUSK_INTENSITY + e.powf(0.6) * (1.0 - DUSK_INTENSITY)).min(1.0)
        }
    }

    /// What colour the **direct** light is, at luminance one.
    ///
    /// **Hue only. How bright it is stays [`sun_intensity`]'s job**, and
    /// keeping the two apart is the whole design: a sunset is not merely
    /// a dim noon, and a dim noon is not orange. Normalising to
    /// luminance one means adding this to the shading model changed the
    /// exposure of the game by nothing at all -- only what colour the
    /// light arriving at a surface is.
    ///
    /// That matters more than it sounds. Multiplying an albedo by a
    /// *scalar* keeps its hue and its saturation identical at every
    /// brightness, which is the definition of a material that does not
    /// respond to its light -- and it is exactly what makes a rendered
    /// world look moulded out of plastic. A lit face and a shaded face
    /// of the same block should not be the same colour twice at
    /// different volumes.
    ///
    /// Three regimes, because there are three lights in a day:
    ///
    /// * **Overhead** -- barely warm. Direct sunlight through little
    ///   atmosphere is close to white, and pushing it further is what
    ///   makes a midday screenshot look like a filter.
    /// * **At the horizon** -- strongly orange. The light is coming
    ///   through a great deal more air, which is a physical fact and
    ///   also the best-looking half hour in any game that has one.
    /// * **Below it** -- cool. Moonlight is sunlight off a grey rock,
    ///   and the blue is the eye's, not the moon's; either way it is
    ///   what night looks like and what stops the small hours reading as
    ///   underexposed afternoon.
    pub fn sun_color(&self) -> Vec3 {
        const NOON: Vec3 = Vec3::new(1.00, 0.97, 0.91);
        const HORIZON: Vec3 = Vec3::new(1.00, 0.62, 0.34);
        const MOON: Vec3 = Vec3::new(0.72, 0.80, 1.00);

        let e = self.sun_elevation();
        let colour = if e >= 0.0 {
            // Fast out of the orange: the sun spends very little of the
            // day near the horizon, and a linear ramp leaves the whole
            // morning looking like dawn.
            HORIZON.lerp(NOON, smoothstep(0.0, 0.22, e))
        } else {
            HORIZON.lerp(MOON, smoothstep(0.0, -0.12, e))
        };

        // ...and the weather takes the colour out of it as well as the
        // brightness. Overcast light is the sky's own diffuse white,
        // because there is no direct beam left to be warm.
        normalised(colour.lerp(Vec3::splat(1.0), 1.0 - self.daylight_factor()))
    }

    /// What colour the **fill** light is: the sky itself, at luminance
    /// one.
    ///
    /// The other half of the same idea. Outdoors, the light reaching a
    /// face the sun cannot see comes from the sky, and the sky is blue
    /// -- so a shadow is not a darker version of the lit surface, it is
    /// a *cooler* one. That single relation is most of what the eye uses
    /// to read a surface as real, and its absence is most of what reads
    /// as plastic.
    ///
    /// Taken from [`sky_color`] rather than invented, so the light in
    /// the world and the sky over it cannot disagree -- including when
    /// the weather turns the sky grey, at which point the fill goes grey
    /// with it on its own.
    pub fn fill_color(&self) -> Vec3 {
        normalised(self.sky_color())
    }

    pub fn sky_color(&self) -> Vec3 {
        // Toward a flat storm grey rather than simply darker: a rain
        // cloud is not a dim blue sky, and darkening the blue is what
        // makes weather in most games read as dusk arriving early.
        const OVERCAST: Vec3 = Vec3::new(0.42, 0.44, 0.48);
        let clear = self.clear_sky_color();
        let weathered = clear.lerp(
            OVERCAST * self.clear_sun_intensity().max(0.25),
            1.0 - self.daylight_factor(),
        );
        // ...and the cloud that the bolt is inside lights up with it.
        // Toward white rather than brighter: what a player sees is the
        // deck itself go pale for an instant, which is what tells them
        // the storm is overhead rather than over the next valley.
        weathered.lerp(Vec3::ONE, FLASH_SKY * self.flash())
    }

    /// The sky the weather is drawn over: what it would look like with
    /// nothing falling.
    fn clear_sky_color(&self) -> Vec3 {
        let e = self.sun_elevation();
        let night_sky = self.night_sky();
        if e >= 0.25 {
            DAY_SKY
        } else if e >= 0.0 {
            SUNSET_SKY.lerp(DAY_SKY, smoothstep(0.0, 0.25, e))
        } else if e >= -0.2 {
            night_sky.lerp(SUNSET_SKY, smoothstep(-0.2, 0.0, e))
        } else {
            night_sky
        }
    }

    /// The deep night's sky colour under tonight's moon. See `MOONLESS_SKY`.
    fn night_sky(&self) -> Vec3 {
        NIGHT_SKY * (MOONLESS_SKY + (FULL_MOON_SKY - MOONLESS_SKY) * self.moonlight())
    }

    /// [`sun_color`](Self::sun_color), for a lighting step.
    ///
    /// **Golden for most of the morning, not only at the horizon.** The
    /// Simple ramp leaves the orange by the time the sun is thirteen
    /// degrees up and is near-white from there on, which is right for a
    /// light that is the whole of what a face receives. At Balanced it is
    /// not: the shader hands the part of the light below the half-Lambert
    /// floor to the sky's cool fill (see `shade_lit`), and a warm key laid
    /// over a cool fill mixes back toward neutral on a lit face. So the
    /// key carries more warmth for longer -- amber to about six degrees,
    /// honey to about eighteen, and a noon that is still a shade to the
    /// yellow side of white -- and what reaches a sunlit face is the
    /// warmth that was asked for rather than the plain noon it would have
    /// cancelled back to. `the_noon_sun_is_warm_and_not_a_filter_at_every_step`
    /// holds the noon end honest.
    ///
    /// **The first ramp was too timid, and the pictures said so.** It was
    /// gold to six degrees and honey to eighteen; photographed over the
    /// savanna (`what_the_lighting_looks_like`), golden hour at eighteen
    /// degrees came out indistinguishable from Simple, and the whole
    /// frame at dawn was *less* warm than Simple's (red less blue 25
    /// against 46, at the same brightness) -- the cooler shade had eaten
    /// the warmth and nothing had put it back. So gold now lasts to ten
    /// degrees, honey to twenty-seven, and noon sits as far to the yellow
    /// side of white as the test lets it.
    pub fn sun_color_for(&self, quality: crate::engine::lighting::Quality) -> Vec3 {
        if quality.is_simple() {
            return self.sun_color();
        }
        const EMBER: Vec3 = Vec3::new(1.00, 0.50, 0.22);
        const GOLD: Vec3 = Vec3::new(1.00, 0.70, 0.36);
        const HONEY: Vec3 = Vec3::new(1.00, 0.83, 0.56);
        const NOON: Vec3 = Vec3::new(1.00, 0.92, 0.78);
        const MOON: Vec3 = Vec3::new(0.70, 0.80, 1.00);

        let e = self.sun_elevation();
        let colour = if e >= 0.45 {
            HONEY.lerp(NOON, smoothstep(0.45, 0.80, e))
        } else if e >= 0.18 {
            GOLD.lerp(HONEY, smoothstep(0.18, 0.45, e))
        } else if e >= 0.0 {
            EMBER.lerp(GOLD, smoothstep(0.0, 0.18, e))
        } else {
            EMBER.lerp(MOON, smoothstep(0.0, -0.12, e))
        };
        normalised(colour.lerp(Vec3::splat(1.0), 1.0 - self.daylight_factor()))
    }

    /// [`fill_color`](Self::fill_color), for a lighting step.
    ///
    /// **The sky's own colour, with some of its saturation taken out.**
    /// At Balanced the fill carries nearly half of what a sunlit top
    /// receives and all of what a face in shadow does, and the raw sky
    /// normalised to luminance one is `(0.71, 1.07, 1.23)` at noon: laid
    /// over grey stone at that share it turned a shaded wall teal, which
    /// is a filter rather than shade. Seven tenths of the way toward the
    /// sky was the first try, and it was still too much: a canopy at dawn
    /// lost the gold Simple gave it and came out a neutral green. Just
    /// over half is plainly cooler than the key, which is the relation the
    /// eye reads, and leaves the world its own colours.
    ///
    /// **And under a low sun the shade takes on the sunset.** The sky that
    /// lights a face turned away from the sun at dusk is not the lavender
    /// overhead; a great deal of it is the glowing band on the horizon.
    /// Leaving that out made every shaded face at sunset violet, which is
    /// the one moment warm shade is right. So the fill leans toward the
    /// glow's colour by as much as the glow is there -- nothing at noon,
    /// four tenths of the way at its peak.
    pub fn fill_color_for(&self, quality: crate::engine::lighting::Quality) -> Vec3 {
        if quality.is_simple() {
            return self.fill_color();
        }
        const SATURATION: f32 = 0.55;
        const SUNSET_SHARE: f32 = 0.4;
        let sky = Vec3::ONE.lerp(normalised(self.sky_color_for(quality)), SATURATION);
        let glow = self.horizon_glow(quality);
        normalised(sky.lerp(normalised(glow.truncate()), glow.w * SUNSET_SHARE))
    }

    /// [`sky_color`](Self::sky_color), for a lighting step: the one colour
    /// of the sky overhead, which the fog is drawn from.
    ///
    /// **Noon is the same flat blue at every step**, because that is what
    /// the player asked the sky to be. What changes is the evening. Simple
    /// turns the *whole* sky orange while the sun sets, and since the fog
    /// is this colour, so is every distant hill in every direction -- the
    /// world looks as if it were seen through amber glass, and the side
    /// away from the sun is as orange as the side toward it. Past Simple
    /// the sky away from the sun goes to a dusky lavender and then a deep
    /// blue-violet twilight, and the orange is put back only where it
    /// belongs, around the sun, by [`horizon_glow`](Self::horizon_glow).
    pub fn sky_color_for(&self, quality: crate::engine::lighting::Quality) -> Vec3 {
        if quality.is_simple() {
            return self.sky_color();
        }
        // Both a shade less violet than the first pass, which painted
        // dusk over the savanna a saturated purple -- pretty in one
        // picture and a filter in the next thousand.
        const DUSK: Vec3 = Vec3::new(0.60, 0.56, 0.68);
        const TWILIGHT: Vec3 = Vec3::new(0.20, 0.19, 0.33);
        const OVERCAST: Vec3 = Vec3::new(0.42, 0.44, 0.48);

        let e = self.sun_elevation();
        let night_sky = self.night_sky();
        let clear = if e >= 0.25 {
            DAY_SKY
        } else if e >= 0.0 {
            DUSK.lerp(DAY_SKY, smoothstep(0.0, 0.25, e))
        } else if e >= -0.10 {
            TWILIGHT.lerp(DUSK, smoothstep(-0.10, 0.0, e))
        } else if e >= -0.22 {
            night_sky.lerp(TWILIGHT, smoothstep(-0.22, -0.10, e))
        } else {
            night_sky
        };
        clear.lerp(
            OVERCAST * self.clear_sun_intensity().max(0.25),
            1.0 - self.daylight_factor(),
        )
    }

    /// The glow on the horizon under a low sun: its colour in `xyz`, how
    /// strongly it replaces the sky's own colour in `w`, 0..1.
    ///
    /// **A mix toward a colour, not light added on top.** Added, a strong
    /// orange over a lavender sky clips its red and lands on salmon pink;
    /// mixed, the horizon under the sun is the colour named here and the
    /// sky beside it is the colour it was.
    ///
    /// Where it is drawn is the shaders' business (`horizon_glow` in both
    /// `shader.wgsl` and `sky.wgsl`, which must agree or the edge of the
    /// world shows as a line): a lobe around the sun's compass bearing,
    /// fading upward from the horizon. This is only *how much* and *what
    /// colour*, and both follow the elevation:
    ///
    /// * nothing above about twenty-five degrees -- the flat noon sky is
    ///   untouched, as the player asked for it;
    /// * a thin honey band through the morning and afternoon, amber from
    ///   six degrees down, flame at the horizon, and crimson then a
    ///   dusky rose once the sun is under it -- the colour a real sky
    ///   keeps in the west for half an hour after sunset;
    /// * gone by about thirteen degrees below, which is where the sky
    ///   itself has gone to night.
    ///
    /// Weather takes it away twice over (the square of what is left of
    /// the sky), because a sunset behind a closing deck does not fade in
    /// step with the light -- it is the first thing to go.
    pub fn horizon_glow(&self, quality: crate::engine::lighting::Quality) -> glam::Vec4 {
        if quality.is_simple() {
            return glam::Vec4::ZERO;
        }
        const HONEY: Vec3 = Vec3::new(1.00, 0.80, 0.52);
        const AMBER: Vec3 = Vec3::new(1.00, 0.62, 0.32);
        const FLAME: Vec3 = Vec3::new(1.00, 0.47, 0.22);
        const CRIMSON: Vec3 = Vec3::new(0.78, 0.30, 0.26);
        const ROSE: Vec3 = Vec3::new(0.42, 0.18, 0.30);
        const PEAK: f32 = 0.85;

        let e = self.sun_elevation();
        let colour = if e >= 0.25 {
            HONEY
        } else if e >= 0.08 {
            AMBER.lerp(HONEY, smoothstep(0.08, 0.25, e))
        } else if e >= 0.0 {
            FLAME.lerp(AMBER, smoothstep(0.0, 0.08, e))
        } else if e >= -0.10 {
            CRIMSON.lerp(FLAME, smoothstep(-0.10, 0.0, e))
        } else {
            ROSE.lerp(CRIMSON, smoothstep(-0.22, -0.10, e))
        };
        let rising = smoothstep(0.42, 0.02, e);
        let setting = smoothstep(-0.22, -0.02, e);
        let clear = 1.0 - self.overcast.clamp(0.0, 1.0);
        colour.extend(PEAK * rising * setting * clear * clear)
    }

    /// Light scattered around the sun, added to the sky and to the
    /// distance in its direction: a colour in `xyz`, already scaled by its
    /// strength, and `w` unused. Only at High; zero otherwise.
    ///
    /// Strongest and warmest low down, where the light crosses the most
    /// air and the haze toward the sun is what a real morning looks like;
    /// weak and nearly white overhead. Nothing at night -- the moon's
    /// light is a floor, not a source anything scatters -- and nothing
    /// under weather, which is the scattering taken to its end.
    pub fn sun_haze(&self, quality: crate::engine::lighting::Quality) -> glam::Vec4 {
        if quality != crate::engine::lighting::Quality::High {
            return glam::Vec4::ZERO;
        }
        const LOW: Vec3 = Vec3::new(1.00, 0.66, 0.36);
        const HIGH: Vec3 = Vec3::new(1.00, 0.95, 0.84);
        let e = self.sun_elevation();
        let up = smoothstep(-0.06, 0.04, e);
        let low_sun = 1.0 - smoothstep(0.05, 0.6, e);
        let strength = up * (0.14 + 0.22 * low_sun) * (1.0 - self.overcast.clamp(0.0, 1.0));
        (LOW.lerp(HIGH, 1.0 - low_sun) * strength).extend(0.0)
    }

    pub fn clock_string(&self) -> String {
        let minutes = (self.time_of_day * 24.0 * 60.0) as i32;
        format!("{:02}:{:02}", (minutes / 60) % 24, minutes % 60)
    }
}

/// A colour scaled to luminance one, so it carries hue and nothing else.
///
/// Rec. 709 weights: the eye is not equally sensitive to the three
/// channels, and dividing by a flat average would make a blue fill
/// genuinely darker than a white one rather than merely bluer.
fn normalised(colour: Vec3) -> Vec3 {
    const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);
    let luminance = colour.dot(LUMA);
    if luminance > 1e-4 {
        colour / luminance
    } else {
        Vec3::splat(1.0)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far out the client has to be before a sync nobody set the clock for
/// is a jump rather than a glide.
///
/// Two hundredths of a day, which at the thirty-minute day this game runs
/// is thirty-six seconds -- far more than a hitch leaves behind and far
/// less than the difference between a menu at dusk and a world at noon.
/// Midnight needs no care of its own any more: the hours compared are the
/// world's age in days (`Sky::shown`), in which a hundredth before midnight
/// is a hundredth away, not most of a day.
const SNAP_BEYOND: f32 = 0.02;

#[cfg(test)]
#[path = "sky_tests.rs"]
mod tests;
